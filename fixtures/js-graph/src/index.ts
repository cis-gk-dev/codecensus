import React from 'react';
import { chunk } from 'lodash/fp';
import { Kit } from '@acme/internal-kit';
import { start } from './app/main';
import { Orders } from '@app/orders';
import lib from '@lib';
import { shout } from '#util/strings';
import { Button } from '@acme/ui';
import { Icon } from '@acme/ui/icon';
import fs from 'node:fs';
import './styles.css';
import { helper } from 'src/lib/helper';

export * from './app/base';
export { legacy } from './legacy.cjs';

const legacy = require('./legacy.cjs');
const lazy = import('./lazy');
const loaded = await import(`./locale/${navigator.language}`);
const plugin = require(process.env.PLUGIN);

start(new Orders(), React, chunk, Kit, lib, shout, Button, Icon, fs, legacy, lazy, loaded, plugin, helper);
